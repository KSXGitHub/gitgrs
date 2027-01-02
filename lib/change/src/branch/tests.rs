use super::{
    MergeState, create_branch, delete_branch, merge_state, rename_branch, set_upstream,
    unset_upstream,
};
use crate::{
    ChangeError,
    testing::{branch, log, new_fixture, open, ref_name, revision},
};
use bstr::ByteSlice;
use gitgrs_fixture::Fixture;
use gitgrs_git::{BranchName, UnknownOrigin};
use pretty_assertions::assert_eq;
use std::{ffi::OsStr, fs, os::unix::ffi::OsStrExt};

const NAMED: &str = "A U Thor <author@example.com>";

/// A clone of a repository with the branches `main` and `topic`, with `main`
/// checked out. The first fixture is the remote.
fn cloned() -> (Fixture, Fixture) {
    let origin = new_fixture();
    origin.commit_file("file", "1", "first");
    origin.git(["branch", "topic"]);
    let clone = Fixture::empty_directory();
    let url = origin.path().to_str().unwrap();
    clone.git(["clone", "--quiet", url, "."]);
    clone.git(["config", "user.name", "A U Thor"]);
    clone.git(["config", "user.email", "author@example.com"]);
    (origin, clone)
}

fn config(fixture: &Fixture) -> String {
    String::from_utf8(fixture.read(".git/config")).unwrap()
}

fn refs(fixture: &Fixture) -> String {
    fixture.git(["for-each-ref", "--format=%(refname) %(symref)"])
}

#[test]
fn a_new_branch_starts_at_the_commit_and_logs_it() {
    let fixture = new_fixture();
    let first = revision_of(&fixture, "first");
    fixture.commit("second");
    create_branch(&open(&fixture), &branch("topic"), first, None).unwrap();
    assert_eq!(revision(&fixture, "topic"), first);
    assert_eq!(fixture.git(["branch", "--show-current"]), "main");
    assert_eq!(
        log(&fixture, "refs/heads/topic"),
        [format!("{NAMED}\tbranch: Created from {first}")],
    );
    assert_eq!(config(&fixture).matches("[branch").count(), 0);
}

fn revision_of(fixture: &Fixture, message: &str) -> gitgrs_git::CommitId {
    fixture.commit(message);
    revision(fixture, "HEAD")
}

#[test]
fn a_new_branch_follows_the_upstream_it_is_given() {
    let (_origin, clone) = cloned();
    let upstream = ref_name("refs/remotes/origin/topic");
    let commit = revision(&clone, "HEAD");
    create_branch(&open(&clone), &branch("topic"), commit, Some(&upstream)).unwrap();
    assert_eq!(
        clone.git(["rev-parse", "--abbrev-ref", "topic@{upstream}"]),
        "origin/topic",
    );
}

#[test]
fn a_branch_is_not_created_when_its_upstream_is_unusable() {
    let fixture = new_fixture();
    let commit = revision_of(&fixture, "first");
    fixture.git(["update-ref", "refs/remotes/gone/topic", "HEAD"]);
    for name in ["refs/remotes/gone/topic", "refs/tags/v1"] {
        let upstream = ref_name(name);
        let outcome = create_branch(&open(&fixture), &branch("topic"), commit, Some(&upstream));
        assert!(matches!(
            outcome,
            Err(ChangeError::NotTracked(UnknownOrigin::Untracked(named))) if named == upstream,
        ));
    }
    assert_eq!(fixture.git(["branch", "--list", "topic"]), "");
}

#[test]
fn a_name_that_is_taken_is_refused_even_at_the_same_commit() {
    let fixture = new_fixture();
    let commit = revision_of(&fixture, "first");
    let outcome = create_branch(&open(&fixture), &branch("main"), commit, None);
    assert!(matches!(outcome, Err(ChangeError::BranchExists(name)) if name == branch("main")));
}

/// The library takes them for paths, which Windows would refuse.
const NOT_FOR_WINDOWS: [&str; 9] = [
    "fix->it",
    r#"a"b"#,
    "a<b",
    "a|b",
    "release/v1./x",
    "aux",
    "con/x",
    "nul.txt",
    "x/com1",
];

#[test]
fn a_branch_can_have_a_name_that_windows_forbids() {
    let fixture = new_fixture();
    let first = revision_of(&fixture, "first");
    let repository = open(&fixture);
    for name in NOT_FOR_WINDOWS {
        create_branch(&repository, &branch(name), first, None).unwrap();
        assert_eq!(revision(&fixture, name), first, "{name}");
        rename_branch(&repository, &branch(name), &branch("usual")).unwrap();
        rename_branch(&repository, &branch("usual"), &branch(name)).unwrap();
        assert_eq!(revision(&fixture, name), first, "{name}");
        let below = format!("{name}/below");
        let error = create_branch(&repository, &branch(&below), first, None).unwrap_err();
        assert!(matches!(error, ChangeError::RefInTheWay { .. }), "{error}");
        delete_branch(&repository, &branch(name)).unwrap();
        create_branch(&repository, &branch(&below), first, None).unwrap();
        fixture.git(["pack-refs", "--all"]);
        let error = create_branch(&repository, &branch(name), first, None).unwrap_err();
        assert!(matches!(error, ChangeError::RefInTheWay { .. }), "{error}");
        delete_branch(&repository, &branch(&below)).unwrap();
    }
    assert_eq!(refs(&fixture), "refs/heads/main ");
}

#[test]
fn a_branch_cannot_be_called_like_the_pointer_to_the_current_one() {
    let fixture = new_fixture();
    let commit = revision_of(&fixture, "first");
    let outcome = create_branch(&open(&fixture), &branch("HEAD"), commit, None);
    assert!(matches!(outcome, Err(ChangeError::ReservedName(_))));
}

#[test]
fn a_branch_cannot_be_a_directory_of_another_one() {
    let fixture = new_fixture();
    let commit = revision_of(&fixture, "first");
    fixture.git(["branch", "a/b"]);
    fixture.git(["pack-refs", "--all"]);
    for (name, existing) in [("a", "refs/heads/a/b"), ("a/b/c", "refs/heads/a/b")] {
        let outcome = create_branch(&open(&fixture), &branch(name), commit, None);
        let error = outcome.unwrap_err();
        assert!(
            matches!(&error, ChangeError::RefInTheWay { existing: named, .. } if *named == ref_name(existing)),
            "{error}",
        );
    }
}

#[test]
fn a_renamed_branch_keeps_its_log_and_configuration_and_stays_checked_out() {
    let (_origin, clone) = cloned();
    clone.commit("second");
    clone.git(["config", "branch.main.description", "text"]);
    let old = log(&clone, "refs/heads/main");
    rename_branch(&open(&clone), &branch("main"), &branch("trunk")).unwrap();
    let entry = format!("{NAMED}\tBranch: renamed refs/heads/main to refs/heads/trunk");
    assert_eq!(
        log(&clone, "refs/heads/trunk"),
        [old, vec![entry.clone()]].concat(),
    );
    assert_eq!(log(&clone, "HEAD").last(), Some(&entry));
    assert_eq!(
        clone.git(["status", "--short", "--branch"]),
        "## trunk...origin/main [ahead 1]",
    );
    assert_eq!(clone.git(["config", "branch.trunk.description"]), "text");
    assert_eq!(config(&clone).matches("[branch").count(), 1);
    assert!(!clone.join(".git/refs/heads/main").exists());
    assert!(!clone.join(".git/logs/refs/heads/main").exists());
}

#[test]
fn a_branch_is_renamed_from_and_to_a_name_that_is_not_utf_8() {
    let fixture = new_fixture();
    fixture.commit("first");
    let names = [&b"caf\xE9"[..], b"th\xE9"];
    let [old, new] = names.map(|name| BranchName::new(name).unwrap());
    for (from, to) in [(branch("main"), old.clone()), (old, new)] {
        rename_branch(&open(&fixture), &from, &to).unwrap();
    }
    assert_eq!(fixture.read(".git/HEAD"), b"ref: refs/heads/th\xE9\n");
    let entry = b"Branch: renamed refs/heads/caf\xE9 to refs/heads/th\xE9\n";
    let logs = fixture.join(".git/logs");
    let log = logs.join(OsStr::from_bytes(b"refs/heads/th\xE9"));
    for log in [fixture.read(log), fixture.read(logs.join("HEAD"))] {
        assert!(log.ends_with(entry), "{}", log.as_bstr());
    }
}

#[test]
fn a_branch_that_is_not_checked_out_leaves_the_current_one_alone() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.git(["branch", "topic"]);
    fixture.git(["pack-refs", "--all"]);
    rename_branch(&open(&fixture), &branch("topic"), &branch("other")).unwrap();
    assert_eq!(fixture.git(["branch"]), "* main\n  other");
    assert_eq!(log(&fixture, "HEAD").len(), 1);
}

#[test]
fn a_branch_can_move_below_its_own_name_and_back() {
    let fixture = new_fixture();
    let commit = revision_of(&fixture, "first");
    rename_branch(&open(&fixture), &branch("main"), &branch("main/old")).unwrap();
    assert_eq!(fixture.git(["branch", "--show-current"]), "main/old");
    assert_eq!(log(&fixture, "refs/heads/main/old").len(), 2);
    rename_branch(&open(&fixture), &branch("main/old"), &branch("main")).unwrap();
    assert_eq!(revision(&fixture, "refs/heads/main"), commit);
    assert_eq!(log(&fixture, "refs/heads/main").len(), 3);
}

#[test]
fn an_unborn_or_unknown_branch_cannot_be_renamed() {
    let fixture = new_fixture();
    let outcome = rename_branch(&open(&fixture), &branch("main"), &branch("other"));
    assert!(matches!(outcome, Err(ChangeError::NoSuchBranch(name)) if name == branch("main")));
}

#[test]
fn a_rename_never_replaces_another_branch() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.git(["branch", "other"]);
    let outcome = rename_branch(&open(&fixture), &branch("main"), &branch("other"));
    assert!(matches!(outcome, Err(ChangeError::BranchExists(_))));
    assert_eq!(fixture.git(["branch"]), "* main\n  other");
}

#[test]
fn a_branch_of_another_worktree_is_neither_renamed_nor_deleted() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.git(["worktree", "add", "--quiet", "-b", "linked", "tree"]);
    let in_use = |outcome| {
        matches!(
            outcome,
            Err(ChangeError::BranchInUse { work_dir, .. }) if work_dir.ends_with("tree"),
        )
    };
    let repository = open(&fixture);
    let linked = branch("linked");
    assert!(in_use(rename_branch(
        &repository,
        &linked,
        &branch("other")
    )));
    assert!(in_use(delete_branch(&repository, &linked)));
}

#[test]
fn another_worktree_is_no_obstacle_to_the_other_branches() {
    let (_origin, clone) = cloned();
    clone.git(["branch", "free"]);
    clone.git(["worktree", "add", "--quiet", "-b", "linked", "linked"]);
    for (from, to) in [("main", "trunk"), ("free", "freed")] {
        rename_branch(&open(&clone), &branch(from), &branch(to)).unwrap();
    }
    assert_eq!(clone.git(["branch", "--show-current"]), "trunk");
}

#[test]
fn a_branch_whose_log_cannot_be_read_keeps_its_name() {
    let (_origin, clone) = cloned();
    fs::remove_file(clone.join(".git/logs/refs/heads/main")).unwrap();
    clone.write(".git/logs/refs/heads/main/file", "");
    let before = refs(&clone);
    let outcome = rename_branch(&open(&clone), &branch("main"), &branch("trunk"));
    assert!(
        matches!(outcome, Err(ChangeError::File { .. })),
        "{outcome:?}",
    );
    assert_eq!(refs(&clone), before);
}

#[test]
fn deleting_a_branch_deletes_its_log_and_configuration() {
    let (_origin, clone) = cloned();
    clone.git(["branch", "--track", "topic", "origin/topic"]);
    delete_branch(&open(&clone), &branch("topic")).unwrap();
    assert_eq!(clone.git(["branch", "--list", "topic"]), "");
    assert!(!clone.join(".git/logs/refs/heads/topic").exists());
    assert!(!config(&clone).contains("topic"));
    assert!(config(&clone).contains(r#"[branch "main"]"#));
}

#[test]
fn the_branch_that_is_checked_out_cannot_be_deleted() {
    let fixture = new_fixture();
    fixture.commit("first");
    let outcome = delete_branch(&open(&fixture), &branch("main"));
    assert!(matches!(outcome, Err(ChangeError::BranchInUse { .. })));
    let outcome = delete_branch(&open(&fixture), &branch("none"));
    assert!(matches!(outcome, Err(ChangeError::NoSuchBranch(_))));
}

/// `topic` has a commit of its own, which neither `main` nor its upstream holds
/// until they are moved there.
#[test]
fn a_branch_is_merged_if_its_upstream_has_it_or_else_the_current_one() {
    let (_origin, clone) = cloned();
    clone.git(["switch", "--quiet", "topic"]);
    clone.commit("more");
    clone.git(["branch", "plain"]);
    clone.git(["switch", "--quiet", "main"]);
    let state = |name| merge_state(&open(&clone), &branch(name)).unwrap();
    let neither = MergeState {
        into_head: false,
        into_upstream: Some(false),
    };
    assert_eq!((state("topic"), neither.is_merged()), (neither, false));
    clone.git(["update-ref", "refs/remotes/origin/topic", "topic"]);
    let pushed = MergeState {
        into_upstream: Some(true),
        ..neither
    };
    assert_eq!((state("topic"), pushed.is_merged()), (pushed, true));
    let plain = MergeState {
        into_upstream: None,
        ..neither
    };
    assert_eq!((state("plain"), plain.is_merged()), (plain, false));
    clone.git(["merge", "--quiet", "--ff-only", "plain"]);
    let merged = MergeState {
        into_head: true,
        ..plain
    };
    assert_eq!((state("plain"), merged.is_merged()), (merged, true));
    clone.commit("after the merge");
    assert_eq!(state("plain"), merged);
}

/// `git branch -d` goes by the upstream as well.
#[test]
fn a_branch_that_follows_a_local_one_is_merged_if_that_has_it() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.git(["branch", "topic"]);
    fixture.commit("second");
    fixture.git(["branch", "--set-upstream-to=main", "topic"]);
    fixture.git(["switch", "--quiet", "--orphan", "lonely"]);
    fixture.commit("alone");
    let state = || merge_state(&open(&fixture), &branch("topic")).unwrap();
    assert_eq!(
        state(),
        MergeState {
            into_head: false,
            into_upstream: Some(true),
        },
    );
    fixture.git(["switch", "--quiet", "topic"]);
    fixture.commit("more");
    fixture.git(["branch", "copy"]);
    fixture.git(["switch", "--quiet", "copy"]);
    assert_eq!(
        state(),
        MergeState {
            into_head: true,
            into_upstream: Some(false),
        },
    );
    let git = fixture.try_git_in(fixture.path(), ["branch", "-d", "topic"]);
    assert!(!git.status.success());
}

#[test]
fn an_upstream_can_be_a_local_branch_and_can_be_taken_back() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.git(["branch", "topic"]);
    let topic = branch("topic");
    set_upstream(&open(&fixture), &topic, &ref_name("refs/heads/main")).unwrap();
    let upstream = ["for-each-ref", "--format=%(upstream)", "refs/heads/topic"];
    assert_eq!(fixture.git(upstream), "refs/heads/main");
    unset_upstream(&open(&fixture), &topic).unwrap();
    assert_eq!(fixture.git(upstream), "");
    assert!(!config(&fixture).contains("topic"));
    let missing = set_upstream(
        &open(&fixture),
        &branch("none"),
        &ref_name("refs/heads/main"),
    );
    assert!(matches!(missing, Err(ChangeError::NoSuchBranch(_))));
}

#[test]
fn a_new_upstream_replaces_the_old_one() {
    let (_origin, clone) = cloned();
    let topic = ref_name("refs/remotes/origin/topic");
    set_upstream(&open(&clone), &branch("main"), &topic).unwrap();
    assert_eq!(
        clone.git(["config", "--get-all", "branch.main.merge"]),
        "refs/heads/topic",
    );
    assert!(refs(&clone).contains("refs/remotes/origin/main"));
}

/// Git reads the address, and the library does not.
#[test]
fn a_remote_with_its_port_in_brackets_has_upstreams() {
    let (_origin, clone) = cloned();
    clone.git(["remote", "add", "other", "[git@host:22]:/repo"]);
    clone.git(["update-ref", "refs/remotes/other/topic", "HEAD"]);
    for remote in ["origin", "other"] {
        let topic = ref_name(&format!("refs/remotes/{remote}/topic"));
        set_upstream(&open(&clone), &branch("main"), &topic).unwrap();
        let upstream = clone.git(["for-each-ref", "--format=%(upstream)", "refs/heads/main"]);
        assert_eq!(upstream, topic.to_string());
        let state = merge_state(&open(&clone), &branch("main")).unwrap();
        assert_eq!(state.into_upstream, Some(true));
    }
}

/// Git does not know the file `junk`, which keeps the directory `old` from making
/// way for a reference.
#[test]
fn a_branch_whose_new_name_cannot_be_written_keeps_its_name_and_its_log() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.git(["branch", "old/name"]);
    fixture.write(".git/refs/heads/old/junk.lock", "");
    let facts = || {
        let entries = log(&fixture, "refs/heads/old/name");
        (fixture.git(["for-each-ref"]), entries)
    };
    let before = facts();
    rename_branch(&open(&fixture), &branch("old/name"), &branch("old")).unwrap_err();
    assert_eq!(facts(), before);
}
