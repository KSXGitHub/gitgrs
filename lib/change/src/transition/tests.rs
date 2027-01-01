//! What becomes of a file that the user marked with `git update-index`, here and
//! with git.

use crate::{
    ChangeError, CheckoutTarget, Destination, FastForward, MergeSource, ResetMode, checkout,
    cherry_pick, merge, reset,
    testing::{copy, files, new_fixture, open, revision},
};
use gitgrs_fixture::Fixture;
use gitgrs_git::{CommitId, Repository};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::fs;

mod failing_disk;
mod last_step;

const MARKS: [&str; 2] = ["--skip-worktree", "--assume-unchanged"];

type Operation = fn(&Repository, CommitId, &Cancel) -> Result<(), ChangeError>;

/// What git calls an operation that moves to a commit, and the operation itself.
const OPERATIONS: [(&[&str], Operation); 4] = [
    (&["reset", "--hard"], |repository, to, cancel| {
        reset(repository, to, ResetMode::Hard, cancel)
    }),
    (&["checkout", "--detach"], |repository, to, cancel| {
        checkout(repository, &CheckoutTarget::Commit(to), cancel).map(drop)
    }),
    (&["merge", "--ff"], |repository, to, cancel| {
        let source = MergeSource::Commit(to);
        let allow = FastForward::Allow;
        merge(repository, &source, &Destination::Head, allow, cancel).map(drop)
    }),
    (&["cherry-pick"], |repository, to, cancel| {
        cherry_pick(repository, to, &Destination::Head, cancel).map(drop)
    }),
];

/// `main` has `file` and `other`. Every branch changes `other`, and does to `file`
/// what the name of the branch says.
fn branches() -> Fixture {
    let fixture = new_fixture();
    fixture.write("file", "1");
    fixture.write("other", "1");
    fixture.commit("first");
    for name in ["changed", "deleted", "kept"] {
        fixture.git(["switch", "--quiet", "--create", name, "main"]);
        fixture.write("other", "2");
        match name {
            "changed" => fixture.write("file", "2"),
            "deleted" => fs::remove_file(fixture.join("file")).unwrap(),
            _ => {}
        }
        fixture.commit(name);
    }
    fixture.git(["switch", "--quiet", "main"]);
    fixture
}

/// The files, and the index with the paths that it skips. Git takes the other mark
/// off a file that it replaces, and the crate leaves it.
fn described(fixture: &Fixture) -> String {
    let index = fixture.git(["ls-files", "--stage", "-v"]);
    format!("{}{}", files(fixture.path()), index.replace("h ", "H "))
}

/// Go to every branch in every way, with a `file` that is marked and then changed.
fn compare(mark: &str, change: fn(&Fixture)) {
    let fixture = branches();
    for (arguments, operation) in OPERATIONS {
        for to in ["changed", "deleted", "kept"] {
            let [ours, theirs] = [(); 2].map(|()| {
                let directory = Fixture::empty_directory();
                copy(&fixture, &directory);
                directory.git(["update-index", "--refresh"]);
                directory.git(["update-index", mark, "file"]);
                change(&directory);
                directory
            });
            let output = theirs.try_git_in(theirs.path(), [arguments, &[to]].concat());
            let outcome = operation(&open(&ours), revision(&ours, to), &Cancel::default());
            let context = format!("{mark}, {arguments:?} {to}: {outcome:?}, {output:?}");
            assert_eq!(described(&ours), described(&theirs), "{context}");
            let is_same = match outcome {
                Ok(()) => output.status.success(),
                Err(ChangeError::Collisions(_)) => !output.status.success(),
                Err(_) => false,
            };
            assert!(is_same, "{context}");
        }
    }
}

#[test]
fn an_edited_file_that_is_marked_is_never_replaced_by_another_version() {
    for mark in MARKS {
        compare(mark, |fixture| fixture.write("file", "by the user"));
    }
}

#[test]
fn a_marked_file_that_holds_no_edit_follows() {
    for mark in MARKS {
        compare(mark, |_| {});
        compare(mark, |fixture| {
            fs::remove_file(fixture.join("file")).unwrap();
        });
    }
}

/// Git takes the mark off a file that is there.
#[test]
fn a_file_that_a_sparse_checkout_leaves_out_is_like_any_other_once_it_is_there() {
    for to in ["changed", "deleted", "kept"] {
        let fixture = branches();
        fixture.git(["sparse-checkout", "set", "--no-cone", "/other"]);
        fixture.write("file", "by the user");
        let commit = revision(&fixture, to);
        reset(&open(&fixture), commit, ResetMode::Hard, &Cancel::default()).unwrap();
        assert!(!files(fixture.path()).contains("by the user"), "{to}");
        assert_eq!(fixture.git(["status", "--porcelain"]), "", "{to}");
    }
}
