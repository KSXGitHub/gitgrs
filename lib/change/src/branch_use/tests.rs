use super::BranchUse;
use crate::{
    ChangeError, ChangeResult, CheckoutTarget, Destination, checkout, cherry_pick, delete_branch,
    rename_branch,
    testing::{branch, new_fixture, open},
};
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

/// `topic` and `main` change the same line, and a worktree at `linked` has `free`. `topic` is
/// checked out.
fn diverged() -> Fixture {
    let fixture = new_fixture();
    fixture.commit_file("file", "1", "first");
    for name in ["topic", "main"] {
        fixture.git(["switch", "--quiet", "--force-create", name, "main"]);
        fixture.commit_file("file", name, name);
    }
    fixture.git(["worktree", "add", "--quiet", "-b", "free", "linked"]);
    fixture.git(["switch", "--quiet", "topic"]);
    fixture
}

fn rebase(fixture: &Fixture, backend: &str) {
    let arguments = ["rebase", "--quiet", backend, "main"];
    let output = fixture.try_git_in(fixture.path(), arguments);
    assert!(!output.status.success());
}

fn bisect(fixture: &Fixture) {
    fixture.git(["bisect", "start", "HEAD", "HEAD~1"]);
    fixture.git(["switch", "--quiet", "--detach", "HEAD~1"]);
}

fn rename(repository: &Repository) -> ChangeResult<()> {
    rename_branch(repository, &branch("topic"), &branch("renamed"))
}

fn delete(repository: &Repository) -> ChangeResult<()> {
    delete_branch(repository, &branch("topic"))
}

fn pick(repository: &Repository) -> ChangeResult<()> {
    let commit = repository.resolve("main".into())?;
    let onto = Destination::Branch(branch("topic"));
    cherry_pick(repository, commit, &onto, &Cancel::default()).map(drop)
}

fn switch(repository: &Repository) -> ChangeResult<()> {
    let target = CheckoutTarget::Branch(branch("topic"));
    checkout(repository, &target, &Cancel::default()).map(drop)
}

fn assert_refused(
    repository: &Repository,
    operations: &[fn(&Repository) -> ChangeResult<()>],
    expected: BranchUse,
) {
    for operation in operations {
        let outcome = operation(repository);
        assert!(
            matches!(&outcome, Err(ChangeError::BranchInUse { by, .. }) if *by == expected),
            "{outcome:?}",
        );
    }
}

#[test]
fn a_branch_stays_while_it_is_rebased() {
    for backend in ["--merge", "--apply"] {
        let fixture = diverged();
        rebase(&fixture, backend);
        let here = open(&fixture);
        assert_refused(&here, &[rename, delete, pick], BranchUse::Rebased);
        let elsewhere = Repository::open(&fixture.join("linked")).unwrap();
        let all = [rename, delete, pick, switch];
        assert_refused(&elsewhere, &all, BranchUse::Rebased);
        fixture.write("file", "both");
        fixture.git(["add", "file"]);
        fixture.git(["-c", "core.editor=true", "rebase", "--continue"]);
        assert_eq!(fixture.git(["branch", "--show-current"]), "topic");
        rename(&here).unwrap();
    }
}

#[test]
fn a_branch_stays_while_it_is_bisected() {
    let fixture = diverged();
    bisect(&fixture);
    let here = open(&fixture);
    assert_refused(&here, &[rename, delete, pick], BranchUse::Bisected);
    let elsewhere = Repository::open(&fixture.join("linked")).unwrap();
    let all = [rename, delete, pick, switch];
    assert_refused(&elsewhere, &all, BranchUse::Bisected);
    // Git lets the user go back to the branch during the bisection as well.
    switch(&here).unwrap();
    fixture.git(["bisect", "reset"]);
    rename(&here).unwrap();
}

#[test]
fn the_other_branches_are_free_during_a_rebase() {
    let fixture = diverged();
    rebase(&fixture, "--merge");
    rename_branch(&open(&fixture), &branch("main"), &branch("trunk")).unwrap();
    assert_eq!(
        fixture.git(["branch", "--list", "trunk", "main"]),
        "  trunk",
    );
}

/// A rebase with `--update-refs` moves every branch on its way.
#[test]
fn a_branch_that_a_rebase_moves_along_is_left_alone() {
    let fixture = diverged();
    fixture.git(["switch", "--quiet", "--create", "above"]);
    fixture.commit_file("other", "1", "above");
    let arguments = ["rebase", "--quiet", "--update-refs", "main"];
    let output = fixture.try_git_in(fixture.path(), arguments);
    assert!(!output.status.success());
    let deletion = fixture.try_git_in(fixture.path(), ["branch", "-D", "topic"]);
    assert!(!deletion.status.success());
    assert_refused(&open(&fixture), &[rename, delete, pick], BranchUse::Rebased);
}
