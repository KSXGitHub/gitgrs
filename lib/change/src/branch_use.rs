//! The worktrees that need a branch where it is, which are not only those that have it checked
//! out.

use crate::{ChangeError, ChangeResult};
use bstr::{BStr, ByteSlice};
use derive_more::Display;
use gitgrs_git::BranchName;
use gix::refs::FullName;
use std::{fs, io, path::Path};

#[cfg(test)]
mod tests;

/// What a worktree does with a branch.
#[derive(Clone, Copy, Debug, Display, Eq, PartialEq)]
pub enum BranchUse {
    #[display("checked out")]
    CheckedOut,
    /// The branch moves when the rebase ends.
    #[display("being rebased")]
    Rebased,
    /// The branch is checked out again when the bisection ends.
    #[display("being bisected")]
    Bisected,
}

/// Fail if another worktree uses the branch.
pub(crate) fn refuse_use_elsewhere(
    local: &gix::Repository,
    branch: &BranchName,
) -> ChangeResult<()> {
    let name = branch.ref_name()?.into();
    if local.worktrees()?.is_empty() {
        return Ok(());
    }
    for other in local.worktrees_including_main()? {
        // One that was deleted without telling git is no reason to fail.
        let Ok(other) = other else { continue };
        if other.git_dir() == local.git_dir() {
            continue;
        }
        if other.head_name()?.as_ref() == Some(&name) {
            return Err(in_use(&other, branch, BranchUse::CheckedOut));
        }
        refuse_operation(&other, branch, &name)?;
    }
    Ok(())
}

/// Fail if another worktree uses the branch, or if an operation that is in progress here
/// goes back to it in the end. Git neither renames nor moves such a branch.
pub(crate) fn refuse_use(local: &gix::Repository, branch: &BranchName) -> ChangeResult<()> {
    refuse_operation(local, branch, &branch.ref_name()?.into())?;
    refuse_use_elsewhere(local, branch)
}

fn refuse_operation(
    worktree: &gix::Repository,
    branch: &BranchName,
    name: &FullName,
) -> ChangeResult<()> {
    match operation_on(worktree, branch, name.as_bstr())? {
        None => Ok(()),
        Some(by) => Err(in_use(worktree, branch, by)),
    }
}

fn in_use(worktree: &gix::Repository, branch: &BranchName, by: BranchUse) -> ChangeError {
    let directory = worktree.workdir().unwrap_or(worktree.git_dir());
    ChangeError::BranchInUse {
        branch: branch.clone(),
        by,
        work_dir: directory.to_owned(),
    }
}

/// Where a rebase keeps the name of its branch, and those of the other branches that it moves with
/// `rebase.updateRefs`.
const HOLDING_REBASED: [&str; 3] = [
    "rebase-merge/head-name",
    "rebase-merge/update-refs",
    "rebase-apply/head-name",
];

/// What an operation that is in progress in a worktree does with the branch.
fn operation_on(
    worktree: &gix::Repository,
    branch: &BranchName,
    name: &BStr,
) -> ChangeResult<Option<BranchUse>> {
    let git_dir = worktree.git_dir();
    for file in HOLDING_REBASED {
        if names(&git_dir.join(file), &[name])? {
            return Ok(Some(BranchUse::Rebased));
        }
    }
    let started_at = names(&git_dir.join("BISECT_START"), &[branch.as_bstr(), name])?;
    Ok(started_at.then_some(BranchUse::Bisected))
}

/// Whether a file of git holds one of the names on a line of its own.
fn names(path: &Path, names: &[&BStr]) -> ChangeResult<bool> {
    match fs::read(path) {
        Ok(content) => Ok(content.lines().any(|line| names.contains(&line.as_bstr()))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(ChangeError::file(path)(error)),
    }
}
