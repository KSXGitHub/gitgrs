//! Operations that write all files, but cannot make a ref name the new commit.

use crate::{
    ChangeError, CheckoutTarget, Destination, FastForward, MergeOutcome, MergeSource, ResetMode,
    checkout, checkout_conflicts, cherry_pick, merge, reset,
    testing::{branch, new_fixture, open, ref_name, revision, state},
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::fs;

type Operation = fn(&Fixture) -> Result<(), ChangeError>;

/// Every branch has another `file` than the commit that they start from, and `other` adds
/// one. `main` is checked out.
fn branches() -> Fixture {
    let fixture = new_fixture();
    fixture.commit_file("file", "1", "first");
    for name in ["third", "other"] {
        fixture.git(["switch", "--quiet", "--create", name, "main"]);
        fixture.commit_file("file", name, name);
    }
    fixture.commit_file("added", "1", "added");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("b", "1", "second");
    fixture
}

fn switch(fixture: &Fixture) -> Result<(), ChangeError> {
    let target = CheckoutTarget::Branch(branch("other"));
    checkout(&open(fixture), &target, &Cancel::default()).map(drop)
}

fn hard_reset(fixture: &Fixture) -> Result<(), ChangeError> {
    let commit = revision(fixture, "other");
    reset(&open(fixture), commit, ResetMode::Hard, &Cancel::default())
}

fn mixed_reset(fixture: &Fixture) -> Result<(), ChangeError> {
    let commit = revision(fixture, "other");
    reset(&open(fixture), commit, ResetMode::Mixed, &Cancel::default())
}

fn pick(fixture: &Fixture) -> Result<(), ChangeError> {
    let commit = revision(fixture, "other");
    cherry_pick(
        &open(fixture),
        commit,
        &Destination::Head,
        &Cancel::default(),
    )
    .map(drop)
}

fn merge_other(fixture: &Fixture, to: &Destination) -> Result<MergeOutcome, ChangeError> {
    let source = MergeSource::Ref(ref_name("refs/heads/other"));
    merge(
        &open(fixture),
        &source,
        to,
        FastForward::Allow,
        &Cancel::default(),
    )
}

fn merge_here(fixture: &Fixture) -> Result<(), ChangeError> {
    merge_other(fixture, &Destination::Head).map(drop)
}

fn accept_conflicts(fixture: &Fixture) -> Result<(), ChangeError> {
    match merge_other(fixture, &Destination::Branch(branch("third")))? {
        MergeOutcome::Conflicts(conflicts) => {
            checkout_conflicts(&open(fixture), &conflicts, &Cancel::default()).map(drop)
        }
        _ => Ok(()),
    }
}

fn assert_taken_back(obstacle: &str, operations: &[Operation]) {
    for operation in operations {
        let fixture = branches();
        fs::remove_file(fixture.join(obstacle)).ok();
        fixture.write(format!("{obstacle}/file"), "");
        let before = state(&fixture, fixture.path());
        operation(&fixture).unwrap_err();
        assert_eq!(state(&fixture, fixture.path()), before);
        assert!(!fixture.join(".git/MERGE_HEAD").exists());
    }
}

#[test]
fn nothing_changes_if_the_log_cannot_be_written() {
    let operations: [Operation; 6] = [
        switch,
        hard_reset,
        mixed_reset,
        pick,
        merge_here,
        accept_conflicts,
    ];
    assert_taken_back(".git/logs/HEAD", &operations);
}

#[test]
fn nothing_changes_if_the_way_back_cannot_be_recorded() {
    let operations: [Operation; 4] = [hard_reset, mixed_reset, merge_here, accept_conflicts];
    assert_taken_back(".git/ORIG_HEAD", &operations);
}
